import java.util.*;
import l.L.*;

public class Main {
    static class T<Z> extends Q {
    }

    static String of(Object o) {
        return "Object";
    }

    static String of(List<String> o) {
        return "List";
    }

    static void raw(Q.M p, W.M w, T.M t, O.J.M j) {
        p.f = 1;
        w.f = 2;
        j.f = "j";
        B<Integer>.M a = p;
        B<Integer>.M b = w;
        B<Integer>.M c = t;
        B<Integer>.M d = j;
        System.out.println(of(p.f) + " " + of(w.f) + " " + of(t.f) + " " + of(j.f));
    }

    static void typed(S.M s, Q<String>.M q, O<List<String>>.J.M j) {
        System.out.println(of(s.f) + " " + of(q.f) + " " + of(j.f));
    }

    public static void main(String[] args) {
        raw(new S().new M(), new W().new M(), new T<String>().new M(), new O<String>().new J().new M());
        typed(new S().new M(), new Q<String>().new M(), new O<List<String>>().new J().new M());
    }
}
