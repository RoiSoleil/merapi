class Child extends lib.Base {
    void write(int v) { super.a = v; super.a++; super.a += 1; super.o = null; super.r[0] = 1; int x = super.a; }
    void qualified(int v) { Child.super.a = v; this.a = v; a = v; }
    class In { void t(int v) { Child.super.a = v; Child.super.a++; Child.this.a = v; a = v; int x = a; } }
    Runnable r = () -> { super.a = 1; int x = super.a; };
}
