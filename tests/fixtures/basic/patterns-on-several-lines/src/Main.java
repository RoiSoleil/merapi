public class Main { record R(int a, Object b) {}
 static boolean a(Object o) { return o
    instanceof
     String s
     && s != null; }
 static int b(Object o) {
   if (
     o
       instanceof R(
          int x,
          String y) && x > 2)
     return x;
   return o
     instanceof
       R(var x,
         var y) ? x
     : 3; }
 static void c(Object o) {
   while (o
     instanceof
        Integer i)
     o = i + 1; }
 static boolean d(Object o) { return o
    instanceof
     String s; }
 static boolean e(Object o) { return o
    instanceof
     R(int s,
       var z); }
 public static void main(String[] v) { System.out.println(a("s") + " " + b(new R(3, "x")) + " " + d(2)); }
}
