public class A {
    void m(boolean c) {
        L: {
            while (c) {
                continue L;
            }
        }
        M: while (c) {
            N: {
                continue M;
            }
        }
        O: P: while (c) {
            continue O;
        }
        Q: R: while (c) {
            continue R;
        }
    }
}
