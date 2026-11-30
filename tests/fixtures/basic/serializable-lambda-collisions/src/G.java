import java.io.*;
import java.util.*;
import java.util.function.Supplier;
public class G {
  interface S extends Supplier<String>, Serializable {}
  static S m8() { return () -> "m8"; }
  static S m23() { return () -> "m23"; }
  static S m24() { return () -> "m24"; }
  static S m33() { return () -> "m33"; }
  static S m63() { return () -> "m63"; }
  static S m73() { return () -> "m73"; }
  static S m112() { return () -> "m112"; }
  static S m148() { return () -> "m148"; }
  static S m151() { return () -> "m151"; }
  static S z0() { return () -> "z0"; }
  static S z1() { return () -> "z1"; }
  public static void main(String[] a) throws Exception {
    List<Object> all = new ArrayList<>();
    all.add(m8());
    all.add(m23());
    all.add(m24());
    all.add(m33());
    all.add(m63());
    all.add(m73());
    all.add(m112());
    all.add(m148());
    all.add(m151());
    all.add(z0());
    all.add(z1());
    ByteArrayOutputStream b = new ByteArrayOutputStream();
    try (ObjectOutputStream o = new ObjectOutputStream(b)) { o.writeObject(all); }
    try (ObjectInputStream in = new ObjectInputStream(new ByteArrayInputStream(b.toByteArray()))) {
      for (Object x : (List<?>) in.readObject()) System.out.println(((Supplier<?>) x).get());
    }
  }
}
