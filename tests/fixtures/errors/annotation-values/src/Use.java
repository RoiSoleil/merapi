import java.lang.annotation.*;

@interface A {
    int value();
    String name() default "x";
}

@interface Cls {
    Class<? extends Number> value();
}

@interface En {
    Kind value();
}

@interface Arr {
    int[] value();
}

@interface Nest {
    A value();
}

enum Kind { X, Y }

class NotAnno { }

class Use {
    static final int C = 1;
    int nonConst = 2;
    static Kind k = Kind.X;

    @A(nonConst) int notConstant;
    @A(value = "s") int wrongType;
    @Unknown int unknownAnno;
    @Cls(String.class) int wrongClass;
    @Cls(C) int notClass;
    @En(k) int notEnum;
    @Arr({1, "two"}) int badElement;
    @Arr(new int[] {1}) int newArray;
    @Nest(1) int notAnnotation;
    @A(@Nest(@A(1))) int annotationForInt;
    @A(value = Use.C + 1, name = "a" + C) int ok;
    @A(C > 0 ? 1 : 2) int conditional;
    @A(m()) int call;
    @NotAnno int notAnno;
    @A(nope = 1, value = 1) int unknownElement;
    @A(hashCode = 1, value = 1) int inherited;

    static int m() {
        return 1;
    }
}
