package t; // TODO file level
/* TODO: head
   second FIXME a TODO b */
import java.util.*;
@SuppressWarnings("a") // TODOx no XXX yes
class Literals { // FIXME TODO same message
	@interface A { String v() default "d"; B b() default @B("q"); String w() default "z"; }
	@interface B { String value(); }
	@A(v = "1", b = @B("2"), w = "3") String f = "4" + "5"; //$NON-NLS-1$
	@Deprecated(since = "1") String g = "6"; //$NON-NLS-1$ //$NON-NLS-2$
	//$NON-NLS-1$ whole line
	String h = """
		text "x"
		"""; //$NON-NLS-1$
	String i = """
		text
		""" + "k"; //$NON-NLS-2$
	/** TODO doc task
	 * @todo lower TODO */
	void m(String s) { m("a"); m("b"); /* //$NON-NLS-1$ */ } //$NON-NLS-1$ TODO after
	void n(String s) { switch (s) { case "c": /**/ m("\n\t"); } char c = 'x'; } //$NON-NLS-x$
	int p; //$NON-NLS-1$
	void q() { Runnable r = () -> m("lam"); Object o = new Object() { String z = "an"; }; assert o != null : "as"; } //$NON-NLS-3$ //$NON-NLS-1$
	// todo lower, Todo mixed, TODO
	/* TODO*/ /*TODO x*/ // TODO	tab	
	enum E { X("e"); E(String s) { } } record R(String s) { static String t = "r"; } //$NON-NLS-1$
}
//TODO end
