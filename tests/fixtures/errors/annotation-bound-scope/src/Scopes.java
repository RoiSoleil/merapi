import java.lang.annotation.*;

@InnerTA
class Scopes<@InnerTA T extends @InnerTA Object> {
    @Target(ElementType.TYPE_USE)
    @interface InnerTA { };
}

@Target(ElementType.FIELD)
@interface DA {}

@Target(ElementType.FIELD)
@interface DB {}

class TargetOrder<@DA T extends @DB Object> {}

class MethodTargetOrder {
    <@DA T extends @DB Object> void m() {}
}
