package p1;

import p2.C2;
import p2.C3;

public class C1 {
    void m(String s) {
        System.out.print("String.");
    }

    public void m(CharSequence s) {
        System.out.print("CharSequence.");
    }

    static <T extends C2> void viaBound(T t) {
        t.m("bound");
    }

    public static void main(String[] args) {
        C1 c = new C2();
        ((C2) c).m("hallo");
        c.m("hallo");
        viaBound(new C2());
        new C3().m("three");
        new C4().m("four");
        new C5().m("five");
        System.out.println();
    }
}

class C4 extends C3 {
}

class C5 extends C1 {
}
