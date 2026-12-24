package u_g;
import java.util.function.*; public class Main { static void p(Object o){ System.out.print(o + " "); } static void m(String x){ final String k = true ? "q" : x; class L { String g(){ return k; } } p(new L().g()); p(k == "q"); } public static void main(String[] a){ m("e"); } }
