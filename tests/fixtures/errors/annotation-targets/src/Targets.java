import java.lang.annotation.*;

@interface A {
    int value();
    String name() default "x";
}

@Target(ElementType.METHOD)
@interface OnlyMethod { }

@Target(ElementType.TYPE_USE)
@interface TypeOnly { }

@Target({ElementType.FIELD, ElementType.FIELD})
@interface Twice { }

@Retention(RetentionPolicy.RUNTIME)
@Repeatable(Rs.class)
@interface R {
    int value();
}

@Retention(RetentionPolicy.RUNTIME)
@interface Rs {
    R[] value();
}

@interface Plain { }

@interface NoValue { }

@Repeatable(NoValue.class)
@interface BadRep { }

@FunctionalInterface
class Targets {
    @A(1) @A(2) int dup;
    @A int missing;
    @A(value = 1, value = 2) int dupElem;
    @OnlyMethod int wrongTarget;
    @Plain @Plain int plainTwice;
    @R(1) @R(2) @Rs({}) int containerToo;
    @BadRep @BadRep int badContainer;

    @TypeOnly void voidMethod() { }

    @OnlyMethod Targets() { }

    void param(@OnlyMethod int p) { }

    @FunctionalInterface void notType() { }

    @R(1) @R(2) int ok;
}
