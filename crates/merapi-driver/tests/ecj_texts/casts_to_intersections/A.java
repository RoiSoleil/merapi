import java.util.*; import java.io.*; class A<T, U extends List<String>> {
  void a0(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Serializable & Cloneable) o; }
  void a1(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Cloneable & Serializable) o; }
  void a2(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Cloneable & Serializable) oa; }
  void a3(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Serializable & Cloneable) oa; }
  void a4(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (List<String> & Serializable & Cloneable) o; }
  void a5(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Serializable & Cloneable) t; }
  void a6(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Serializable & Comparable<String> & Cloneable) (Integer) o; }
  void a7(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Runnable & Serializable) c; }
  void a8(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = (Serializable & Runnable) c; }
 }
