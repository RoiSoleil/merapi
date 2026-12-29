class X {
    void a(int i, final int j) {
        i = 0;
        j = 0;
        i++;
    }

    void b() {
        Object used = 0, unused = 1, both = 2;
        Runnable good = new Runnable() {
            public void run() {
                System.out.println("" + used + both);
            }
        };
        Runnable bad = new Runnable() {
            public void run() {
                System.out.println(unused + 1 + both);
            }
        };
        good.run();
    }
}
