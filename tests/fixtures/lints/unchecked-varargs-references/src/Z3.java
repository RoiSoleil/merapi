import java.util.*;
class Z3 { static class K<U> { K(int a, U... q) { } } static class S<U> { @SafeVarargs S(U... q) { } }
 void a() { new K<>(1, List.of("s")) { }; }
 void b() { new K<>(1, List.of("s")); }
 void c() { Object o = new K<>(1, List.of("s")) { }; }
 void d() { Object o = new S<>(List.of("s")) { }; new S<>(List.of("s")); new S<List<String>>(List.of("s")) { }; K<List<String>> k = new K<>(1) { }; }
}
