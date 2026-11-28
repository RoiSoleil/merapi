public class A {
    A(int x) {
    }
}

class B extends A {
}

class C extends A {
    C() {
    }

    C(String s) {
        System.out.println(s);
    }
}

class D extends A {
    D() {
        super();
    }

    void m() {
        super(1);
    }
}

class E {
    static int s;
    int i;

    static void sm() {
        i = 1;
        this.i = 2;
        im();
        E.im();
        super.toString();
    }

    void im() {
    }
}
