//! Lookup is bound to the same retained image and import that created the environment.
use super::{HostEnvironment, HostShimBindings, Receipts, bind};
use crate::module::{TrustedHostCapability, TrustedHostImports};
use lean_rs_runtime::{LeanCheckedExportError, LeanDeclaration, LeanIo, LeanName, LeanResult, LeanUncheckedExport};

pub(super) struct DeclarationLookup<'lean, 'cap>(
    LeanUncheckedExport<'lean, 'cap, (HostEnvironment<'lean>, LeanName<'lean>), LeanIo<Option<LeanDeclaration<'lean>>>>,
);

impl<'lean, 'cap> DeclarationLookup<'lean, 'cap> {
    #[allow(unsafe_code, reason = "bind the fixed Environment.lean lookup on the attested image")]
    pub(super) fn resolve(
        capability: &'cap TrustedHostCapability<'lean>,
        receipts: &mut Receipts,
    ) -> Result<Self, LeanCheckedExportError> {
        // SAFETY: envQueryDeclaration takes owned Environment and Name and returns IO (Option Declaration).
        // The token attests this exact implementation. bind also checks the symbol kind and ABI slots.
        unsafe { bind(capability, receipts, "lean_rs_host_env_query_declaration") }.map(Self)
    }
}

impl<'lean> HostShimBindings<'lean, '_> {
    /// Look up a declaration under the session's original import attestation.
    ///
    /// # Errors
    /// Rejects a different scope or image before dispatch. Propagates Lean IO and conversion errors.
    pub fn query_declaration_in(
        &self,
        scope: &TrustedHostImports<'lean, '_>,
        environment: &HostEnvironment<'lean>,
        name: LeanName<'lean>,
    ) -> LeanResult<Option<LeanDeclaration<'lean>>> {
        scope.check_capability(self.capability)?;
        if environment
            .origin
            .as_ref()
            .is_none_or(|origin| origin.imports != scope.identity())
        {
            return Err(crate::support::host_module_init(
                "environment belongs to another import scope",
            ));
        }
        self.query_declaration(environment, name)
    }

    /// Look up a declaration in an environment imported by this capability.
    ///
    /// # Errors
    /// Rejects a foreign environment and propagates Lean IO and conversion errors.
    #[allow(
        unsafe_code,
        reason = "the closed lookup transfers only typed objects on its own image"
    )]
    pub fn query_declaration(
        &self,
        environment: &HostEnvironment<'lean>,
        name: LeanName<'lean>,
    ) -> LeanResult<Option<LeanDeclaration<'lean>>> {
        if environment
            .origin
            .as_ref()
            .is_none_or(|origin| !self.capability.owns(&origin.image))
        {
            return Err(crate::support::host_module_init(
                "environment belongs to another retained host capability",
            ));
        }
        // SAFETY: resolve fixed the complete contract on this image. Cloning the environment
        // supplies the owned reference consumed by the synchronous call. Name is owned too.
        unsafe { self.lookup.0.call(environment.clone(), name) }
    }
}
