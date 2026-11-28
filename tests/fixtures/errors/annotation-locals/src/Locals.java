import java.lang.annotation.*;
import java.util.function.Function;

@interface A {
    int value();
}

@Target(ElementType.METHOD)
@interface OnlyMethod { }

@Target(ElementType.TYPE_USE)
@interface TU { }

class Locals {
    void m() {
        @A("x") int a = 1;
        @A int b = 2;
        @OnlyMethod int c = 3;
        @Unknown int d = 4;
        @A(1) @A(2) int e = 5;
        @TU var f = 6;
        java.util.List<@OnlyMethod String> g = null;
        Function<String, String> h = (@OnlyMethod String s) -> s;
        Function<String, String> i = (@A("y") var s) -> s;
        @A(1) @TU int ok = 7;
        java.util.List<@A String> k = null;
    }
}
