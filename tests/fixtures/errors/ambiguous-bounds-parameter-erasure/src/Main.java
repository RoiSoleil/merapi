import java.util.*;
class Main { interface I0 { List g(String s); } interface I1<X> { Collection<String> g(X s); } interface I2 { ArrayList<String> g(String s); }
interface C extends I0, I1<String>, I2 {} static void u(C c){ c.g("a").size(); }
}
