package u_a;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(int x){ final int k = true ? 3 : x; class L { int g(){ return k; } } p(new L().g()); } public static void main(String[] a){ m(5); } }
