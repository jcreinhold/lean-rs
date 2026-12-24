module

/-! Lift a one-sided inverse through the maps used by `rust_type`. Applying
the same lemmas with the functions exchanged proves the other direction. -/
public section
namespace LeanRs.RoundTrip

variable {α β γ δ : Type} {f : α → β} {g : β → α} {p : γ → δ} {q : δ → γ}

theorem unchanged : Function.LeftInverse (id : α → α) id := fun _ => rfl

theorem array (h : Function.LeftInverse g f) :
    Function.LeftInverse (Array.map g) (Array.map f) := by
  intro xs
  rw [Array.map_map]
  exact (Array.map_congr_left (g := id) fun x _ => h x).trans (Array.map_id xs)

theorem option (h : Function.LeftInverse g f) :
    Function.LeftInverse (Option.map g) (Option.map f)
  | none => rfl
  | some x => congrArg some (h x)

theorem prod (h : Function.LeftInverse g f) (k : Function.LeftInverse q p) :
    Function.LeftInverse (Prod.map g q) (Prod.map f p)
  | (x, y) => congr (congrArg Prod.mk (h x)) (k y)

-- An arm with no named type is left untouched by the generated code.
theorem error (h : Function.LeftInverse g f) :
    Function.LeftInverse (Except.mapError g (α := γ)) (Except.mapError f)
  | .error x => congrArg Except.error (h x)
  | .ok _ => rfl

theorem ok (k : Function.LeftInverse q p) :
    Function.LeftInverse (Except.map q (ε := α)) (Except.map p)
  | .error _ => rfl
  | .ok y => congrArg Except.ok (k y)

theorem except (h : Function.LeftInverse g f) (k : Function.LeftInverse q p) :
    Function.LeftInverse (fun x => Except.map q (Except.mapError g x))
      (fun x => Except.map p (Except.mapError f x))
  | .error x => congrArg Except.error (h x)
  | .ok y => congrArg Except.ok (k y)

end LeanRs.RoundTrip
