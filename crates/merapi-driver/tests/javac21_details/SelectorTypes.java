import java.util.*;
class SelectorTypes { enum E { A, B, C } sealed interface S permits X, Y {} record X(int a) implements S {} record Y(S s) implements S {}
 static class C {} static class D extends C {}
 int a(C c) { switch (c) { case null -> { return 1; } case D d -> { return 2; } default -> { return 3; } } }
 int b(E e) { return switch (e) { case null -> 0; case A -> 1; case B, C -> 2; }; }
 int c(E e) { return switch (e) { case A -> 1; case E x when x.ordinal() > 1 -> 2; case E x -> 3; }; }
 int d(S s) { return switch (s) { case X(int q) when q > 1 -> q; case X x -> 1; case Y(X(var z)) -> z; case Y y -> 2; }; }
 <T extends C> int e(T t) { return switch (t) { case D d -> 1; case C c -> 2; }; }
 int f(String s) { switch (s) { case null: return 1; case "a": return 2; case String x when x.isEmpty(): return 4; default: return 3; } }
 int g(Integer i) { return switch (i) { case 1 -> 1; case Integer j when j > 3 -> 2; case Integer j -> 3; }; }
 int h(List<? extends C> l) { return switch (l.get(0)) { case D d -> 1; case C c -> 2; }; }
 int i(E e) { switch (e) { case A: return 2; case null, default: return 1; } }
 int k(Object o) { return switch (o) { case E x -> 2; case C[] y -> 3; default -> 4; }; }
 int l(C[] o) { return switch (o) { case null -> 1; case C[] y -> 3; }; }
}
