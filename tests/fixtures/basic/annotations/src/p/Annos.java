package p;

import java.lang.annotation.*;

public class Annos {
    public enum Color { RED, GREEN, BLUE }

    public static final int BASE = 40;
    public static final String PREFIX = "pre";

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.TYPE, ElementType.METHOD, ElementType.FIELD, ElementType.PARAMETER,
        ElementType.CONSTRUCTOR, ElementType.RECORD_COMPONENT})
    @Documented
    @Inherited
    public @interface Info {
        String value() default "none";
        int number() default BASE + 2;
        long big() default 1L << 40;
        short small() default -3;
        byte tiny() default (byte) 7;
        char letter() default 'x';
        float ratio() default 1.5f;
        double precise() default 2.25;
        boolean flag() default true;
        Color color() default Color.GREEN;
        Class<?> type() default Object.class;
        Class<? extends Number> num() default Integer.class;
        String[] tags() default {};
        int[] counts() default {1, 2, 3};
        Nested nested() default @Nested;
        Nested[] nesteds() default {@Nested(level = 1), @Nested(level = 2)};
    }

    @Retention(RetentionPolicy.RUNTIME)
    public @interface Nested {
        int level() default 0;
        String name() default PREFIX + "-" + "nested";
    }

    @Retention(RetentionPolicy.CLASS)
    public @interface Invisible {
        String value();
    }

    @Retention(RetentionPolicy.SOURCE)
    public @interface SourceOnly { }

    public @interface DefaultRetention {
        int value() default 0;
    }

    @Retention(RetentionPolicy.RUNTIME)
    @Repeatable(Tags.class)
    public @interface Tag {
        String value();
    }

    @Retention(RetentionPolicy.RUNTIME)
    public @interface Tags {
        Tag[] value();
    }

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.TYPE_USE, ElementType.TYPE_PARAMETER})
    public @interface NonNull { }

    @Retention(RetentionPolicy.RUNTIME)
    @Target({ElementType.TYPE_USE, ElementType.METHOD, ElementType.FIELD, ElementType.PARAMETER})
    public @interface Both { }

    @Retention(RetentionPolicy.RUNTIME)
    @Target(ElementType.PACKAGE)
    public @interface PackageMark {
        String value();
    }

    public interface Constants {
        int ANSWER = 42;
        String NAME = "constants";
    }
}
