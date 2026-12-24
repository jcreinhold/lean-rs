#![forbid(unsafe_code)]

use crate::lean_types::{Change, Item, Sample};
use lean_rs::abi::{ByteArray, Int, Nat};

pub fn next(value: u64) -> Result<u64, String> {
    value.checked_add(1).ok_or_else(|| "counter overflow".into())
}

pub fn normalize(label: String) -> Result<String, String> {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        return Err("empty label".into());
    }
    Ok(trimmed.to_lowercase())
}

type Rows = Vec<(u64, Option<String>)>;

pub fn normalize_batch(mut rows: Rows) -> Result<Result<Rows, u64>, String> {
    for (id, label) in &mut rows {
        if let Some(text) = label.take() {
            let Ok(value) = normalize(text) else {
                return Ok(Err(*id));
            };
            *label = Some(value);
        }
    }
    Ok(Ok(rows))
}

// Exercise panic recovery without running the process-wide panic hook.
pub fn unwind(message: String) -> Result<String, String> {
    std::panic::resume_unwind(Box::new(message))
}

pub fn reverse_bytes(bytes: ByteArray) -> Result<ByteArray, String> {
    let mut data = Vec::from(bytes);
    data.reverse();
    Ok(data.into())
}

pub fn next_nat(n: Nat) -> Result<Nat, String> {
    Ok(n + 1_u8)
}

pub fn negate(n: Int) -> Result<Int, String> {
    Ok(-n)
}

type Packet = (ByteArray, (Nat, Int));

pub fn packet((bytes, (count, offset)): Packet) -> Result<Packet, String> {
    Ok((bytes, (count.clone(), offset + Int::from(count))))
}

pub fn check_item(item: Item) -> Result<Result<Item, String>, String> {
    Ok(normalize(item.label).map(|label| Item { label, ..item }))
}

pub fn check_row(item: Item, id: u64) -> Result<Result<Item, u64>, String> {
    Ok(check_item(item)?.map_err(|_| id))
}

pub fn apply_change(change: Change) -> Result<Change, String> {
    fn bump(mut item: Item) -> Item {
        item.quantity += 1_u8;
        item
    }

    Ok(match change {
        Change::Clear => Change::Clear,
        Change::Put(item) => Change::Put(bump(item)),
        Change::Batch(items, priority) => Change::Batch(items.into_iter().rev().map(bump).collect(), priority),
    })
}

fn sample() -> Sample {
    let item = |label: &str, quantity, payload| Item {
        label: label.into(),
        quantity,
        payload,
    };
    let wide = (Nat::from(1_u8) << 200_usize) + 17_u8;
    let signed = Int::from(wide.clone());
    let batch = vec![
        item("empty", Nat::default(), Some(ByteArray::default())),
        item("missing", Nat::from(u64::MAX), None),
        item("next", Nat::from(u64::MAX) + 1_u8, None),
    ];
    Sample {
        lower: Nat::from(u64::MAX >> 1),
        upper: Nat::from(1_u64 << 63),
        offsets: vec![
            Int::from(0),
            Int::from(-1),
            Int::from(i32::MIN) - 1_u8,
            Int::from(i32::MIN),
            Int::from(i32::MAX),
            Int::from(i32::MAX) + 1_u8,
            Int::from(i64::MIN) - 1_u8,
            Int::from(i64::MIN),
            Int::from(i64::MAX),
            Int::from(i64::MAX) + 1_u8,
            -&signed,
            signed,
        ],
        changes: vec![
            None,
            Some(Change::Clear),
            Some(Change::Put(item("λ", wide, Some(ByteArray::from(vec![0, 128, 255]))))),
            Some(Change::Batch(batch, 255)),
        ],
    }
}

// Compare before returning Rust's own value. Inverse conversion bugs could cancel on an echo.
pub fn check_sample(input: Sample) -> Result<Option<Sample>, String> {
    let expected = sample();
    Ok((input == expected).then_some(expected))
}
