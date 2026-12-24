package u_e;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(int x){ int k = true ? 3 : x; Runnable r = () -> p(k); r.run(); new Object(){ void z(){ p(k); } }.z(); } public static void main(String[] a){ m(5); } }
