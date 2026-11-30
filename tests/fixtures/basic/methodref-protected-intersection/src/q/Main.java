package q;

import java.util.function.Supplier;

public class Main extends p.Base {
    interface Rr {
        void zz();
    }

    static class Both extends Main implements Rr {
        public void zz() {
        }
    }

    <U extends Main & Rr, T extends U> String chained(T t) {
        Supplier<String> s = t::v;
        return s.get();
    }

    <T extends Main & Rr> String direct(T t) {
        Supplier<String> s = t::v;
        return s.get();
    }

    public static void main(String[] args) {
        Main m = new Main();
        System.out.println(m.chained(new Both()));
        System.out.println(m.direct(new Both()));
    }
}
