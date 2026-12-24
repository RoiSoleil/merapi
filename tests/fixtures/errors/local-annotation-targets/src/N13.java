import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class N13 { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { @T java.lang.String s; } }
