import java.lang.annotation.*; import java.util.*; import java.util.function.*;
class AnnotatedUnnamed { @Target(ElementType.TYPE_USE) @interface A { } record P(Object a, Object b) { }
 void m(Object o, List<String> l) throws Exception { @A String _ = "x"; for (@A String _ : l) { int q = 1; } try { m(o, l); } catch (@A RuntimeException _) { } try (@A AutoCloseable _ = null) { } Consumer<String> c = (@A String _) -> { @A String z = "a"; }; if (o instanceof P(@A String _, @A Integer i)) { } if (o instanceof @A String _) { } int y = 3; }
}
