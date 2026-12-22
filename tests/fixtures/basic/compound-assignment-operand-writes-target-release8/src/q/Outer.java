package q;

public class Outer extends p.Base {
    public Outer() { }
    Outer me() { return this; }
    static int n; int count; Outer tick() { count++; return this; }
    private int pi = 20; private String ps = "ps"; private static int psi = 3;
    class Inner {
        String a4() { return "" + (o += "" + (o += "b")); }
        String a5() { return "" + (Outer.super.o += "" + (o += "b")); }
        String a6() { return "" + (s += (s = "k") + (s += 1)); }
        String a8() { return "" + (tick().z += (Outer.this.z += 2)) + count; }
        String b1() { return "" + (i += Outer.super.i++); }
        String b2() { return "" + (Outer.super.i -= i++); }
        String b3() { return "" + (tick().i *= --i) + count; }
        String b4() { return "" + (l <<= l++); }
        String b5() { return "" + (Outer.super.l >>= --l); }
        String b6() { return "" + (b += b++); }
        String b7() { return "" + (Outer.super.b += b++); }
        String b8() { return "" + (tick().b += Outer.super.b--) + count; }
        String b9() { return "" + (d += i++ + d++); }
        String c1() { return "" + (i += new Object() { int g() { return i++; } }.g()); }
        String c2() { return "" + (i += new Object() { class M { int g() { return i++; } } int h() { return new M().g(); } }.h()); }
        String c3() { return "" + (i += ((java.util.function.IntSupplier) () -> i++).getAsInt()); }
        String c4() { return "" + (Outer.super.i += new Object() { int g() { return i++; } }.g()); }
        String c5() { return "" + (pi += pi++) + (ps += (ps += "q")) + (psi += psi--) + (tick().pi += pi++) + count; }
        String c6() { return "" + (i += (i = 3)) + (i += i++ + i++); }
        String c7() { i += i++; Outer.super.i += i++; return "" + i; }
        String c8() { return "" + (i <<= Outer.super.l++) + (i >>= l--) + (i >>= i++); }
        String c9() { return "" + (Outer.super.d += Outer.super.d++ + 1L); }
    }
    static void print(String name, java.util.function.Function<Inner, String> run) {
        s = "s";
        l = 7;
        psi = 3;
        System.out.println(name + " " + run.apply(new Outer().new Inner()));
    }
    public static void main(String[] args) {
        print("a4", Inner::a4);
        print("a5", Inner::a5);
        print("a6", Inner::a6);
        print("a8", Inner::a8);
        print("b1", Inner::b1);
        print("b2", Inner::b2);
        print("b3", Inner::b3);
        print("b4", Inner::b4);
        print("b5", Inner::b5);
        print("b6", Inner::b6);
        print("b7", Inner::b7);
        print("b8", Inner::b8);
        print("b9", Inner::b9);
        print("c1", Inner::c1);
        print("c2", Inner::c2);
        print("c3", Inner::c3);
        print("c4", Inner::c4);
        print("c5", Inner::c5);
        print("c6", Inner::c6);
        print("c7", Inner::c7);
        print("c8", Inner::c8);
        print("c9", Inner::c9);
    }
}
