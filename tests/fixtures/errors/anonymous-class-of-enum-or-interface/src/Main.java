class Main {
    enum E { X }
    enum F { Y { } }

    void m() {
        Object o = new E() {};
        o = new F() {};
        o = new Runnable(1) { public void run() {} };
        o = new Runnable(zz) { public void run() {} };
        o = new <String>Runnable() { public void run() {} };
    }
}
