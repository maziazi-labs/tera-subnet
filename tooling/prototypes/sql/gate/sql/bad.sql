select a,b from t where x=1 and (select 1 from u) group by a,b order by a
