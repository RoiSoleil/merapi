package initannos;

import java.lang.annotation.ElementType;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

@Target(ElementType.TYPE_USE)
@Retention(RetentionPolicy.RUNTIME)
@interface A {}

@Target(ElementType.TYPE_USE)
@Retention(RetentionPolicy.RUNTIME)
@interface B {}

@Target(ElementType.TYPE_USE)
@Retention(RetentionPolicy.RUNTIME)
@interface C {}

class I {
    static void use(Object o) {}

    static {
        @A String s = "a";
        use(s);
    }

    static {
        @B String t = "b";
        use(t);
    }
}

class J {
    static void use(Object o) {}

    {
        @A String u = "c";
        use(u);
    }

    J() {
        @C String w = "e";
        use(w);
    }
}

class K {
    static void use(Object o) {}

    {
        @A String u = "c";
        use(u);
    }

    {
        @B String v = "d";
        use(v);
    }

    K() {}
}
