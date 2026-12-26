import java.util.*; import java.io.*; class A<T, U extends List<String>> {
  void a0(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { T[] x = (T[]) c; }
  void a1(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { T[] x = (T[]) s; }
  void a2(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { T[] x = (T[]) o; }
  void a3(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { T[] x = (T[]) oa; }
  void a4(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { List<String>[] x = (List<String>[]) c; }
  void a5(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { List<String>[] x = (List<String>[]) s; }
  void a6(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { List<String>[] x = (List<String>[]) o; }
  void a7(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { List<String>[] x = (List<String>[]) ca; }
  void a8(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { T[][] x = (T[][]) ca; }
  void a9(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { U[] x = (U[]) c; }
  void a10(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { int[] x = (int[]) c; }
  void a11(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { List<?>[] x = (List<?>[]) c; }
  void a12(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { if (c instanceof T[] z) { } }
  void a13(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { if (o instanceof T[] z) { } }
  void a14(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { if (s instanceof List<String>[] z) { } }
  void a15(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { if (ca instanceof T[][] z) { } }
  void a16(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { boolean b = c instanceof T[]; }
  void a17(Cloneable c, Serializable s, Object o, Object[] oa, Cloneable[] ca, T t) { Object x = switch (c) { case T[] q -> 1; default -> 2; }; }
 }
