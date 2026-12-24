import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class H00 {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { for(var x:List.of(new StringBuilder("ab"),new StringBuffer("c"))) System.out.println(x); } }
