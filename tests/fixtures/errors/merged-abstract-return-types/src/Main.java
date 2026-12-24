import java.util.*;
class Main {
    interface J { List<Number> g(String s); }
    interface K { Collection<Integer> g(String s); }
    interface L { List g(String s); }
    interface M { Collection g(String s); }
    interface JKL extends J, K, L { }
    interface KJL extends K, J, L { }
    interface LKJ extends L, K, J { }
    interface JKLM extends J, K, L, M { }
    interface MLKJ extends M, L, K, J { }
    interface KLJ extends K, L, J { }
    interface LJ extends L, J { }
    interface ML extends M, L { }
    interface LM extends L, M { }
    interface MJ extends M, J { }
    static void t(JKL a, KJL b, LKJ c, JKLM d, MLKJ e, KLJ f, LJ g, ML h, LM i, MJ j) {
        int x1 = a.g("").get(0);
        int x2 = b.g("").get(0);
        int x3 = c.g("").get(0);
        int x4 = d.g("").get(0);
        int x5 = e.g("").get(0);
        int x6 = f.g("").get(0);
        int x7 = g.g("").get(0);
        int x8 = h.g("").get(0);
        int x9 = i.g("").get(0);
        int x10 = j.g("").get(0);
        java.util.function.Function<String, Object> z = d::g;
    }
}
