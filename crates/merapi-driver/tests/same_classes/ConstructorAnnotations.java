import java.lang.annotation.*; import java.util.*;
public class ConstructorAnnotations { @Retention(RetentionPolicy.RUNTIME) @interface M { } @Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface U { int value() default 0; }
 void a(String c, int d) { class A { A(@M String s, @U List<@U(1) String> l) { c.length(); } }
  class B<T> { B(@M T s, @U List<@U(1) T> l) { c.length(); } @M B() { } B(@M int x) throws @U(4) Exception { } }
  class C { @Deprecated C(@M List<String> s) { System.out.println(d + c); } class In { In(@M List<@U String> t) { c.length(); } In(@M int i) { } } }
  class E { <T> E(@M List<T> s, @U @M T t) { } }
  class F extends B<String> { F(@M List<String> s) { super(); } @M @U(3) <X extends @U(8) Object> F(X x) { } } }
 record R(@M String s, @U List<@U(1) String> l) { } record S(@M String s) { S { } S(@M @Deprecated int i) { this(""); } }
 void p(String c) { class A { A() { c.length(); } A(@M String s) { c.length(); } } Object o = new ArrayList<@U String>(3) { @M int f; int g = c.length(); }; }
 static void b(String c) { class A { A(@M String s, @U List<@U(1) String> l) { c.length(); } class In { <T> In(@M List<@U T> t) { c.length(); }  } } }
 class I { I(@M String s) { } <T> I(@M List<T> s) { } }
 enum E { X("", null); E(@M String s, @M List<String> l) { } }
 public static void main(String[] a) { } }
