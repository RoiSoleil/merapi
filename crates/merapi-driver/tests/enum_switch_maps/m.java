enum ME { A, B, C }
record MR(int a, String b) { MR { b = b + a; } }
record MS(int... a) { }
class M { static final boolean D = false; static int k;
    enum In { X { int v() { return 1; } }, Y; int v() { return 2; } }
    class Inner { int f(In i) { return switch (i) { case Y -> 1; case X -> 2; }; } }
    int g(ME e) { if (D) { switch (e) { case C: k++; } } return switch (e) { case B -> 1; case C -> 2; case A -> 3; }; }
    int h(In i) { return switch (i) { case X -> k++; default -> 4; }; }
    String s(int x) { return "a" + x + "b" + (x + 1) + new Object() { String t() { return "c" + k; } }.t(); }
    Runnable r() { return () -> k++; } }
