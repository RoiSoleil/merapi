class EA {
    int a;
    final int c = 2;
    final int d;
    int e;
    EA() {
        c = 3;
        d = 4;
        Runnable q = () -> { e = 1; };
        Runnable r = () -> a = 2;
        a = 1;
        super();
    }
}
