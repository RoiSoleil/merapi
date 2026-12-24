import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class N03 { @interface A {} @Target(ElementType.LOCAL_VARIABLE) @interface L {} @Target(ElementType.TYPE_USE) @interface T {} @Target(ElementType.PARAMETER) @interface P {}  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { try (@T var i = new java.io.StringReader("")) {} } }
