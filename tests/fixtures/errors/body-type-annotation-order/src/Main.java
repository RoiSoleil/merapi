import java.lang.annotation.*;
class Main {
    @Target(ElementType.TYPE_USE) @interface A { int value(); }
    int m(Object x) {
        int a = miss1;
        Object b = (@A(q1) Object) x;
        int c = miss2;
        @A(q2) Object d = miss3;
        miss4();
        x = (@A(q3) Object) miss5;
        Runnable r = () -> { miss6(); Object e = (@A(q4) Object) miss7; };
        return miss8;
    }
    Object before = miss9;
    Object field = (@A(q5) Object) miss10;
    static { int a = miss11; Object o = (@A(q6) Object) null; }
    static int count;
    int use() { return this.count + new Other().hidden + new Other().shown; }
    void wrong() { new Other().fixed = 1; Object o = (@A Object) null; int c = miss12; }
}

class Other {
    private static int hidden;
    static int shown;
    static final int fixed = 0;
}
