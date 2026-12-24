import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class N01 { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { if (new Object() instanceof @T @L ArrayList<?> a) {} } }
