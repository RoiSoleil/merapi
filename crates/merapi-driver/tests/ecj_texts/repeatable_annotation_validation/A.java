import java.lang.annotation.*;
@Retention(RetentionPolicy.RUNTIME)
@Repeatable(Container.class)
@interface Foo {}
@Retention(RetentionPolicy.CLASS)
@interface Container { Foo[] value(); }
