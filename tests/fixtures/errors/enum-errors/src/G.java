public class G {
    enum E { A, B;
        E() { super(); }
    }
    enum P { X;
        public P() { }
    }
    enum Q { Y;
        abstract int f();
    }
    static class Sub extends E { }
    static int sw(E e) {
        switch (e) {
            case A: return 1;
            case C: return 2;
            case A: return 3;
        }
        return 0;
    }
    Object o = new E();
}
