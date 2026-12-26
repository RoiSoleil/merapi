class R { static <A> A ap(java.util.function.Function<A, A> f, A a) { return null; }
 void m() { { var x = ap(y -> x, 1); } { var x = x + 1; } { var x = ap(y -> { int x = 2; return y; }, 1); } { var x = new Object() { int x = 1; }; } { var x = switch (1) { default -> { int x = 1; yield x; } }; } { var x = ap((x) -> 1, 1); } }
}
