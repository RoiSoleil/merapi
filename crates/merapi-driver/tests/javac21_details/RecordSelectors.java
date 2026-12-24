class Rs { record P(int a, Object b) { } record Q(long l, boolean z, char c) { }
 int m(Object o) { return switch (o) { case P(int a, String s) -> a; case P(int a, Integer i) when a > i -> i; case P(int a, P(int b, Object c)) -> b; case P(var a, var b) -> a; default -> 0; }; }
 int n(Object o) { switch (o) { case Q(long l, boolean z, char c) when z -> { return 1; } case Q(long l, boolean z, char c) when c == 'a' -> { return 2; } case Q(var l, var z, var c) -> { return 3; } default -> { return 4; } } } }
