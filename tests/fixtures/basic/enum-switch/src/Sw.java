public class Sw {
    enum Op {
        PLUS { int apply(int a, int b) { return a + b; } },
        MINUS { int apply(int a, int b) { return a - b; } };
        abstract int apply(int a, int b);
    }
    enum Plain { A, B }
    static int f(Thread.State s) {
        switch (s) {
            case NEW: return 1;
            case RUNNABLE: return 2;
            default: return 0;
        }
    }
    static int g(java.util.concurrent.TimeUnit u) {
        switch (u) {
            case SECONDS: return 1;
            default: return 0;
        }
    }
    public static void main(String[] args) {
        System.out.println(Op.PLUS.apply(1, 2) + f(Thread.State.NEW) + g(java.util.concurrent.TimeUnit.SECONDS) + Plain.B.ordinal());
    }
}
