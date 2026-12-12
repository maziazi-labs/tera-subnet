type Pair[T] = tuple[T, T]

def first[T](xs: list[T]) -> T:
    match xs:
        case [a, *_]:
            return a
        case _:
            raise ValueError
