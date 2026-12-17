module
public section

@[export demo_sum_as_string]
def sumAsString (a b : UInt64) : String := toString (a + b)

@[export demo_reverse]
def reverseLabels (labels : Array (Option String)) : IO (Array (Option String)) :=
  pure labels.reverse

@[export demo_bounds]
def bounds (lo : Int8) (hi : Int16) : Except String (Int8 × Int16) :=
  if lo.toInt ≤ hi.toInt then .ok (lo, hi) else .error "reversed bounds"
