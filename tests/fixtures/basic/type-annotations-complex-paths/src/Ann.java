import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TA {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TB {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TC {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TD {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TE {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface TF {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @Repeatable(Conts.class) @interface Rep {}
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface Conts { Rep[] value(); }
