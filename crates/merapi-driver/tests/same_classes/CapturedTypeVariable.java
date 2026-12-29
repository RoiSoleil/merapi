import java.io.*; import java.util.function.*;
public class CapturedTypeVariable { interface S extends Supplier<Object>, Serializable { }
 <Y extends Exception> S an(Y y) throws Y { return (S) new Object() { Object o; { o = (S) () -> "a" + (y == null); } }.o; }
 S an2(String y) { return (S) new Object() { Object o = (S) () -> "b" + y; }.o; }
 S lo() { int cap = 3; class N { static S o = () -> "c"; <Q> N(int i) { } } return N.o; }
 static S lo2() { class N { static S o = () -> "d"; int f = 1; } return N.o; }
 public static void main(String[] a) throws Exception { CapturedTypeVariable t = new CapturedTypeVariable(); if (a[0].equals("w")) try (var o = new ObjectOutputStream(new FileOutputStream(a[1]))) { for (S s : new S[] { t.an(new Exception()), t.an2("z"), t.lo(), lo2() }) o.writeObject(s); }
  else try (var i = new ObjectInputStream(new FileInputStream(a[1]))) { for (int k = 0; k < 4; k++) try { System.out.print(((S) i.readObject()).get() + " "); } catch (Exception e) { System.out.print("!" + e.getClass().getSimpleName() + " "); } } } }
