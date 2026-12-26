class E2 {
 void a(int n) { int x = switch (n) { case 1 -> "a"; default -> "b"; }.length(); }
 void c(int n) { foo(switch (n) { case 1 -> "a"; default -> "b"; }.length()); }
 int d(int n) { return switch (n) { case 1 -> new int[1]; default -> new int[2]; }[0]; }
 Object e(int n) { return switch (n) { case 1 -> "a"; default -> "b"; }::length; }
 Object f(int n) { return 1 + switch (n) { case 1 -> "a"; default -> "b"; }.length(); }
 Object g(int n) { return (switch (n) { case 1 -> "a"; default -> "b"; }).length(); }
 int h(int n) { return switch (n) { case 1 -> 1; default -> 2; }++; }
}
