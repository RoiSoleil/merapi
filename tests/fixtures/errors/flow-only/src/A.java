public class A {
    int f(int x) {
        for (int i = 0; i < x; i++) {
            if (i == 3) return i;
        }
    }
    void g() {
        do {
            break;
        } while (true);
        System.out.println("reachable");
        throw new RuntimeException();
    }
    int h() {
        throw new IllegalStateException();
    }
    void k() {
        lbl: while (true) {
            while (true) {
                break lbl;
            }
        }
        int after = 1;
        return;
        ;
    }
}
