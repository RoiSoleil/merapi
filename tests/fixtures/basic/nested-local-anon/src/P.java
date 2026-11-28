import java.io.Serializable;
import java.util.*;

public class P {
    int x = 1;
    String tag;
    P(String tag) { this.tag = tag; }
    class In {
        int v;
        In(int v) throws Exception { this.v = v + x; }
        int get() { return v; }
    }
    static class SB { String s; SB(String s) { this.s = s; } }
    class Ser implements Serializable { }
    class Unused { int k() { return 2; } }
    class In2 extends In {
        In2() throws Exception { super(7); }
    }
    static class Ext extends In {
        Ext(P o) throws Exception { o.super(8); }
    }
    class Clash { int this$0 = 5; int f() { return x + this$0; } }

    String m(P o, final int p) throws Exception {
        int q = p * 2;
        In a = new In(3) { };
        In b = o.new In(4) { int get() { return x + v + q; } };
        SB c = new SB("s" + p) { };
        Object deep = new Object() {
            public String toString() {
                int z = p + q;
                class L2 {
                    String s() { return "" + z + tag; }
                }
                Runnable r = new Runnable() { public void run() { System.out.println(new L2().s()); } };
                r.run();
                return new L2().s();
            }
        };
        return a.get() + " " + b.get() + " " + c.s + " " + deep + " " + new In2().get() + " " + new Ext(o).get() + " " + new Clash().f();
    }

    static String sm(P o) throws Exception {
        In b = o.new In(5) { };
        return "" + b.get();
    }

    P(int n) {
        this("n" + n);
        class Ctor {
            int k() { return n + x; }
        }
        System.out.println(new Ctor().k());
    }

    public static void main(String[] args) throws Exception {
        P o = new P("o");
        System.out.println(o.m(new P("other"), 5));
        System.out.println(sm(o));
        new P(3);
        System.out.println(new P("u").new Unused().k());
        List<String> l = new ArrayList<>();
        l.add("z");
        Iterator<String> it = new Iterator<String>() {
            int i = 0;
            public boolean hasNext() { return i < l.size(); }
            public String next() { return l.get(i++); }
        };
        while (it.hasNext()) System.out.println(it.next());
    }
}
