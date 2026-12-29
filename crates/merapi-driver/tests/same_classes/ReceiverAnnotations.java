import java.lang.annotation.*; import java.util.*;
@Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface B { }
@Retention(RetentionPolicy.RUNTIME) @Target(ElementType.TYPE_USE) @interface U { }
@Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @Repeatable(Rs.class) @interface R { int value(); }
@Retention(RetentionPolicy.RUNTIME) @Target({ElementType.TYPE_USE, ElementType.PARAMETER}) @interface Rs { R[] value(); }
class ReceiverAnnotations<X> {
 void a(@B ReceiverAnnotations<X> this) { } void b(@B @U ReceiverAnnotations<X> this) { } void c(@R(1) @R(2) ReceiverAnnotations<X> this) { } void d(@R(1) @R(2) @U ReceiverAnnotations<X> this) { } void e(ReceiverAnnotations<@B X> this) { } void f(@B ReceiverAnnotations<X> this, @B String s) { } void g(@U ReceiverAnnotations<X> this) { }
 class I { void h(ReceiverAnnotations<X>.@B I this) { } void i(@B ReceiverAnnotations<X>.I this) { } I(@B ReceiverAnnotations<X> ReceiverAnnotations.this) { } I(@B ReceiverAnnotations<X> ReceiverAnnotations.this, @B int k) { } void j(ReceiverAnnotations<X>.@R(1) @R(2) I this) { } }
 public static void main(String[] a) { for (Class<?> k : new Class<?>[] { ReceiverAnnotations.class, ReceiverAnnotations.I.class }) { List<java.lang.reflect.Executable> l = new ArrayList<>(List.of(k.getDeclaredMethods())); l.addAll(List.of(k.getDeclaredConstructors())); l.sort(Comparator.comparing(m -> m.getName() + m.getParameterCount())); for (var m : l) if (!m.getName().equals("main")) { String s = m.getName() + m.getParameterCount(); try { var r = m.getAnnotatedReceiverType(); s += r == null ? "null" : Arrays.toString(r.getAnnotations()); } catch (Throwable t) { s += t; } s += Arrays.deepToString(m.getParameterAnnotations()); for (var q : m.getAnnotatedParameterTypes()) s += Arrays.toString(q.getAnnotations()); System.out.println(s); } } }
}
