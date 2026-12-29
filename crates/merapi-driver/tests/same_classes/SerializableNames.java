import java.io.Serializable; import java.lang.invoke.SerializedLambda; import java.util.function.Supplier;
public class SerializableNames { interface Task<T> extends Supplier<T>, Serializable { }
 static String name(Object l) throws Exception { var m = l.getClass().getDeclaredMethod("writeReplace"); m.setAccessible(true); return ((SerializedLambda) m.invoke(l)).getImplMethodName(); }
 static Object anonymous(String text) { return new Object() { Object nested(String other) { return (Task<String>) () -> text + other; } }.nested("x"); }
 class In { Object o; In() { o = (Task<String>) () -> "" + SerializableNames.this.hashCode(); } In(int i) { o = (Task<String>) () -> "" + i + SerializableNames.this.hashCode() + this; } { Object z = (Task<String>) () -> "" + SerializableNames.this.hashCode(); try { System.out.println("init " + name(z)); } catch (Exception e) { } } }
 public static void main(String[] a) throws Exception { System.out.println(name(anonymous("t")) + " " + name(new SerializableNames().new In().o) + " " + name(new SerializableNames().new In(1).o)); } }
