module m.n {
	exports a.b; requires java.sql; requires java.sql;
	exports p.q; opens p.r.s to x.y;
	uses p.q.Service; uses other.z.Service;
	provides p.q.Service with p.q.impl.Impl; provides java.lang.Runnable with p.q.Run, z.Zed;
}
