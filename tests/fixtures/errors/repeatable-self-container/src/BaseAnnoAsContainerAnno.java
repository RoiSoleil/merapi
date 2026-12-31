import java.lang.annotation.Repeatable;

@Repeatable(Foo.class)
@interface Foo {
    Foo[] value() default {};
}

@Foo @Foo
public class BaseAnnoAsContainerAnno {}

@Repeatable(SelfMissing.class)
@interface SelfMissing {
    SelfMissing[] value();
    int a();
}

@SelfMissing @SelfMissing
class SelfMissingUse {}

class SelfMissingTypes {
    @SelfMissing @SelfMissing String field;
    java.util.List<@SelfMissing @SelfMissing String> list;
}
