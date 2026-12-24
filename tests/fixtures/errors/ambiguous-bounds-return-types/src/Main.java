import java.util.*;
class Main { interface I0 { Collection g(String s); } interface I1 { Collection g(String s); } interface I2 { <Q> List<Q> g(String s); }
interface C extends I0, I1, I2 {} static void u(C c){ c.g("a").toString(); }
}
