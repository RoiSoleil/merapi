class Defaults {
    enum Color { RED, BLUE }
    sealed interface Shape permits Circle, Square { }
    record Circle(int r) implements Shape { }
    record Square(int s) implements Shape { }
    void constants(Color c) { switch (c) { case null -> { } case RED -> { } case BLUE -> { } } }
    void pattern(Color c) { switch (c) { case RED -> { } case Color other -> { } } }
    void unnamed(Color c) { switch (c) { case RED -> { } case Color _ -> { } } }
    void both(Color c) { switch (c) { case RED -> { } case null, default -> { } } }
    void sealed(Shape s) { switch (s) { case Circle _ -> { } case Square _ -> { } } }
    void object(Object o) { switch (o) { case String _ -> { } case Object _ -> { } } }
    void number(int i) { switch (i) { case 1 -> { } } }
}
