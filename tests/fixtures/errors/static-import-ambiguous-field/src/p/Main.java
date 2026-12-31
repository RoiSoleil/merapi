package p;

import static p.Main.C.s;

class Main {
    static class A {
        static String s;
    }

    interface B {
        String s = "";
    }

    static class C extends A implements B {
    }

    Object o = s;
}
