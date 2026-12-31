@interface Ann {
    int value();
}

class A {
    @Ann(K) static int f;
    static final int K = 1;

    @Ann(L) int g;
    int L = 1;

    static Runnable r = () -> { @Ann(M) int x = 0; System.out.println(x); };
    static final int M = 2;

    @Ann(N) static int h;
    int N = 3;

    @Ann(P) int i;
    static int P = 4;
}
