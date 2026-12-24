import java.util.*;
class Main { interface I0<X> { <Q> List<Q> g(String s); } interface I1<X> { X g(String s); } interface I2<X> { <Q> List<Q> g(X s); }
static <Z extends I0<String>&I1&I2<List<String>>> void u(Z c){ c.g("a").toString(); }
}
