package q;

import java.util.AbstractList;
import java.util.function.Supplier;

public class Main extends p.Base {
    class Inner {
        String run() {
            count += 2;
            count++;
            boxed++;
            boxed += 3;
            text += "!";
            total = 4;
            total *= 2;
            Supplier<String> s = () -> hello() + count + shout("x");
            return s.get() + " " + Main.this.hello() + " " + count + " " + boxed + " " + text + " " + total;
        }
    }

    static class Nested extends p.Base {
        String m(Main other) {
            return hello() + count + new Object() { String n() { return hello() + count++; } }.n() + count;
        }
    }

    String local() {
        class Loc {
            String v() { return hello() + count + shout("l"); }
        }
        Runnable r = new Runnable() {
            public void run() { count--; }
        };
        r.run();
        return new Loc().v();
    }

    static class MyList extends AbstractList<String> {
        public String get(int i) { return "x"; }
        public int size() { return 1; }
        class It { int mc() { modCount++; return modCount; } }
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.new Inner().run());
        System.out.println(new Nested().m(m));
        System.out.println(m.local());
        System.out.println(new MyList().new It().mc());
    }
}
