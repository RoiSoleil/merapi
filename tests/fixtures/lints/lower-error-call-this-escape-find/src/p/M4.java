package p;

import java.util.ArrayList;
import java.util.List;

public class M4 {
    public class A {
        public int m(int i) { return i; }
        public List<String> l(List<String> x) { return x; }

        public A(int k) {
            Runnable r = new Runnable() {
                public void run() {
                    int z = m(1);
                    List<String> q = l(new ArrayList<String>());
                    Runnable s = new Runnable() { public void run() { m(2); } };
                }
            };
            super();
            r.run();
            m(3);
        }
    }
}
