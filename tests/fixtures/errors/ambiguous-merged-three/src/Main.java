import java.util.*;
class Main { interface I0 { <Q> List<Q> g(String s); } interface I1 { <Q> List<Q> g(String s); } interface I2 { Iterable<? extends String> g(String s); }
static abstract class C implements I0, I1, I2 {} static void u(C c){ c.g("a").toString(); }
}
