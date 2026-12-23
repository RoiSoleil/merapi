package emptyvars;

class Vars {
    enum E { A, B }

    static {
        try {
            System.out.println();
        } catch (RuntimeException e) {
        }
    }

    static void m() {
        try {
            System.out.println();
        } catch (RuntimeException e) {
        }
    }

    static int s(E e) {
        switch (e) {
            case A:
                return 1;
            default:
                return 2;
        }
    }
}
