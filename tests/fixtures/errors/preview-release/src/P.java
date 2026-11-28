public class P { static String f(int i){ return switch (i) { case byte b -> "byte"; default -> "int"; }; }
 public static void main(String[] a){ Object o = 3; if (o instanceof int x) System.out.println(x); System.out.println(f(3)); } }
